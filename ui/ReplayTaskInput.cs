using System;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Handle a deliberate file drop. Text selection, normal paste and the
    // existing draft stay with their original editor.
    static void AttachReplayDrop(UIElement input, Action<string[]> accept, Action fail)
    {
        input.AllowDrop = true;
        input.PreviewDragOver += (_, e) =>
        {
            if (!e.Data.GetDataPresent(DataFormats.FileDrop, false)) return;
            e.Effects = e.AllowedEffects & DragDropEffects.Copy;
            e.Handled = true;
        };
        input.PreviewDrop += (_, e) =>
        {
            if (!e.Data.GetDataPresent(DataFormats.FileDrop, false)) return;
            e.Handled = true;
            e.Effects = DragDropEffects.None;
            if ((e.AllowedEffects & DragDropEffects.Copy) == 0) return;
            try
            {
                if (e.Data.GetData(DataFormats.FileDrop, false) is string[] paths)
                {
                    accept(paths);
                    e.Effects = DragDropEffects.Copy;
                    return;
                }
            }
            catch (Exception) { }
            fail();
        };
    }

    sealed partial class ReplayDesk
    {
        sealed partial class TaskPanel
        {
            const string TaskFilter = "ReflexReplay task (*.txt)|*.txt";
            internal bool InPicker { get; private set; }
            bool pickerCancelled;

            static string Title(ReplayRequest task) => task.Intent == ReplayIntent.Measure
                ? "Measure folder size" : task.Selection == null ? $"{task.Intent} {task.Extension}" :
                $"{task.Intent} {task.Selection.Code} {task.Extension}";

            bool PickDialog(Func<bool> choose)
            {
                if (!desk.CanSwitch) return false;
                InPicker = true;
                pickerCancelled = false;
                try { return choose() && !pickerCancelled && !desk.disposed && desk.taskPanel == this; }
                finally { InPicker = false; }
            }

            void AcceptDrop(UIElement input, Action<string> accept, string hint) =>
                AcceptFiles(input, paths =>
                {
                    if (paths.Length != 1) throw new InvalidDataException();
                    accept(paths[0]);
                }, hint);

            void AcceptFiles(UIElement input, Action<string[]> accept, string hint) =>
                AttachReplayDrop(input, paths => { if (desk.CanSwitch) accept(paths); },
                    () =>
                    {
                        if (!desk.CanSwitch) return;
                        Invalidate();
                        if (reports?.Proposal != null) ReviewReports();
                        status.Text = hint;
                    });

            readonly Button useNearby;
            ReplayTaskFile.Nearby nearby;

            internal void Import(ReplayRequest task, string path)
            {
                Open(Title(task), task, true);
                var set = ReplayTaskFile.Suggest(path, task);
                if (set == null) return;
                nearby = set;
                useNearby.Content = set.Reference == null ? "Preview In → Out" : $"Use In, Out & {Path.GetFileName(set.Reference)}";
                useNearby.ToolTip = Path.GetDirectoryName(path);
                useNearby.Visibility = Visibility.Visible;
                detail.Text = "Use the folders next to this task or choose your own. No files have been copied.";
            }

            void UseNearby()
            {
                if (!desk.CanSwitch || nearby == null) return;
                var set = ReplayTaskFile.Suggest(nearby.TaskPath, request);
                if (set == null || set.Reference != nearby.Reference)
                {
                    Invalidate();
                    detail.Text = "The task folder changed. Reopen the task or choose the inputs manually.";
                    return;
                }
                from.Text = set.Source;
                to.Text = set.Destination;
                if (set.Reference == null) Preview();
                else CheckReports(new[] { set.Reference });
            }

            void OpenTaskFile(string path)
            {
                if (!desk.CanSwitch) return;
                try
                {
                    if (path == null)
                    {
                        var dialog = new Microsoft.Win32.OpenFileDialog
                        {
                            Title = "Review a saved task", Filter = TaskFilter, CheckFileExists = true,
                            Multiselect = false, RestoreDirectory = true, DereferenceLinks = false
                        };
                        if (!PickDialog(() => dialog.ShowDialog(desk.panel) == true)) return;
                        path = dialog.FileName;
                    }
                    Import(ReplayTaskFile.Read(path), path);
                }
                catch (Exception)
                {
                    Invalidate();
                    status.Text = "Could not read this task";
                    detail.Text = "Choose a plain .txt task saved from a completed Find or Copy.";
                }
            }

            readonly Button saveSelection;

            void SaveTaskFile(bool withSelection)
            {
                if (!desk.CanSwitch || plan?.Template is not ReplayRequest task) return;
                if (withSelection)
                {
                    if (plan.SuggestedSelection == null) return;
                    task = task.Select(plan.SuggestedSelection);
                }
                try
                {
                    var dialog = new Microsoft.Win32.SaveFileDialog
                    {
                        Title = "Save file task without personal paths or selections",
                        Filter = TaskFilter, DefaultExt = ".txt", AddExtension = true, OverwritePrompt = false,
                        FileName = $"Replay {Title(task).Replace(" .", " ")}.txt",
                        RestoreDirectory = true, DereferenceLinks = false
                    };
                    if (!PickDialog(() => dialog.ShowDialog(desk.panel) == true)) return;
                    ReplayTaskFile.Save(dialog.FileName, task);
                    if (withSelection) Remember(task, plan.ApprovedRule);
                    detail.Text = (task.Selection == null ? "Task saved. " : $"Saved the {task.Selection.Code} {task.Selection.Explanation}. ") +
                        (withSelection ? "Repeat and follow-ups now use this limit." :
                        task.RequiredColumns == null ? "Reopen the file to preview fresh matches." :
                        "Choose one correct report when you reopen it. No report data was saved.");
                    (withSelection ? saveSelection : saveTask).Visibility = Visibility.Collapsed;
                }
                catch (Exception) { detail.Text = "Task not saved. Choose a new .txt name in a local folder."; }
            }

            FrameworkElement Folder(string label, TextBox input)
            {
                void Pick(string folder)
                {
                    if (folder == null || !desk.CanSwitch) return;
                    input.Text = folder;
                    if (request?.Intent != ReplayIntent.Photos) Preview();
                }
                var browse = desk.Button("Browse…", () =>
                    Pick(ChooseFolder(label, input == to)));
                AutomationProperties.SetName(browse, "Browse " + label);
                AutomationProperties.SetHelpText(input, "Enter a local path or drop one folder here.");
                AcceptDrop(input, path =>
                {
                    string local = ReplayFilePlan.Folder(path);
                    if (local.Length > input.MaxLength || OrdinaryFile.WithFolder(local, false, _ => local) == null)
                        throw new InvalidDataException();
                    Pick(local);
                }, "Drop one local folder here.");
                input.PreviewKeyDown += (_, e) =>
                {
                    if (e.Key != Key.Enter) return;
                    e.Handled = true;
                    if (request?.Intent != ReplayIntent.Photos) Preview();
                };
                void Tail() => input.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() =>
                {
                    if (!input.IsKeyboardFocused) input.ScrollToHorizontalOffset(input.ExtentWidth);
                }));
                input.TextChanged += (_, _) =>
                {
                    input.ToolTip = input.Text;
                    if (!switching && request?.Intent != ReplayIntent.Photos)
                    {
                        if (input == from && request?.Intent == ReplayIntent.Find) ClearSearch();
                        Invalidate();
                        if (reports?.Proposal != null) ReviewReports();
                        else if (reports != null && reports.Approved == null) NeedReports();
                        else detail.Text = "Press Enter to check the selected folders before continuing.";
                    }
                    if (!input.IsKeyboardFocused) Tail();
                };
                input.LostKeyboardFocus += (_, _) => Tail();
                var caption = Detail(input == to ? "To" : "From");
                caption.VerticalAlignment = VerticalAlignment.Center;
                caption.Width = 48;
                var line = Row(input, browse);
                DockPanel.SetDock(caption, Dock.Left);
                line.Children.Insert(0, caption);
                return line;
            }

            string ChooseFolder(string label, bool create)
            {
                using var dialog = new System.Windows.Forms.FolderBrowserDialog { Description = label, ShowNewFolderButton = create };
                return PickDialog(() => dialog.ShowDialog() == System.Windows.Forms.DialogResult.OK) ? dialog.SelectedPath : null;
            }
        }
    }
}
