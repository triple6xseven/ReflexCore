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
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        TaskPanel taskPanel;
        CancellationTokenSource taskJob;
        bool DoingTask => taskJob != null;
        bool CanSwitch => !Busy && !DoingTask && !choosingOutput && fileJob == null && !disposed;

        internal bool CanPreview(string text) => ReplayRequest.Parse(text, taskPanel?.Previous) != null;

        internal bool OpenRequest(string text)
        {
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
            readonly Button files, recording, preview, apply, stop, again, storage, show, review, collect;
            readonly TextBlock status = Heading("What should I find?", 17), detail = Detail("");
            readonly ListBox results = new() { MaxHeight = 178, Background = Brushes.Transparent, BorderThickness = new Thickness(0) };
            readonly CheckBox restrict = new() { Content = "Only copy reports that pass my approved rule" };
            readonly FrameworkElement source, target;
            ReplayFilePlan plan, lastSearch;
            ReplayRequest request;
            string draft;
            bool switching, cleanup;
            internal ReplayRequest Previous { get; private set; }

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
                shell.Children.Add(Row(Heading("ReflexReplay", 22), files, recording));
                work.Visibility = Visibility.Collapsed;
                Space(shell, work, 12);
                inputs.Children.Add(Detail("Describe a task in English or Russian. Review the next step before it runs."));
                preview = desk.Button("Preview", Preview, true);
                Space(inputs, Row(ask, preview), 8);
                ask.ToolTip = "Copy .ipa from Downloads to Desktop   ·   Найди мне фото котиков   ·   Draft Reddit Hello world";
                ask.PreviewKeyDown += (_, e) => { if (e.Key == Key.Enter) { e.Handled = true; Preview(); } };
                ask.TextChanged += (_, _) => { if (!switching) { draft = null; fields.Visibility = Visibility.Collapsed; Invalidate(); } };
                var examples = new WrapPanel();
                void Suggest(string label, string text) => examples.Children.Add(desk.Button(label, () =>
                { ask.Text = text; Preview(); }));
                Suggest("Find .ipa", "Find .ipa in Downloads");
                Suggest("Copy reports", "Copy .csv from Downloads to Desktop");
                Suggest("Cat photos", "Find photos of cats");
                Suggest("Temp size", "Measure Temp");
                again = desk.Button("Repeat", () => Open($"{Previous.Intent} {Previous.Extension}", Previous));
                again.Visibility = Visibility.Collapsed;
                examples.Children.Add(again);
                Space(inputs, examples, 8);
                fields.Visibility = Visibility.Collapsed;
                FrameworkElement Folder(string label, TextBox input)
                {
                    var browse = desk.Button("Browse…", () =>
                    {
                        var folder = ChooseFolder(label, input == to);
                        if (folder == null) return;
                        input.Text = folder;
                        if (request?.Intent != ReplayIntent.Photos) Preview();
                    });
                    AutomationProperties.SetName(browse, "Browse " + label);
                    void Tail() => input.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() =>
                    {
                        if (!input.IsKeyboardFocused) input.ScrollToHorizontalOffset(input.ExtentWidth);
                    }));
                    input.TextChanged += (_, _) =>
                    {
                        input.ToolTip = input.Text;
                        if (!switching && request?.Intent != ReplayIntent.Photos) Invalidate();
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
                card.Children.Add(Row(status, stop));
                Space(card, detail, 5);
                Space(card, gallery, 5);
                results.SetResourceReference(ForegroundProperty, "Text");
                ScrollViewer.SetHorizontalScrollBarVisibility(results, ScrollBarVisibility.Disabled);
                AutomationProperties.SetName(results, "Matching files");
                results.SelectionChanged += (_, _) => show.IsEnabled = results.SelectedItem != null;
                results.MouseDoubleClick += (_, _) => Reveal();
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
                foreach (var b in new[] { apply, review, collect, show, storage }) actions.Children.Add(b);
                Space(card, actions, 8);
                Space(work, desk.studio.LivingCard(card), 14);
                Invalidate();
            }

            static string ChooseFolder(string label, bool create)
            {
                using var dialog = new System.Windows.Forms.FolderBrowserDialog { Description = label, ShowNewFolderButton = create };
                return dialog.ShowDialog() == System.Windows.Forms.DialogResult.OK ? dialog.SelectedPath : null;
            }

            void Reveal()
            {
                var path = (results.SelectedItem as ReplayFilePlan.Entry)?.Path ?? lastPhoto;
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
                if (desk.Busy && work.Visibility == Visibility.Visible) ShowMode(false);
                files.IsEnabled = recording.IsEnabled = desk.CanSwitch;
                files.SetResourceReference(StyleProperty, work.Visibility == Visibility.Visible ? "LivingPrimary" : "LivingButton");
                recording.SetResourceReference(StyleProperty, work.Visibility == Visibility.Visible ? "LivingButton" : "LivingPrimary");
                if (work.Visibility == Visibility.Visible && !desk.DoingTask && plan?.ApprovedRule != null &&
                    !ReferenceEquals(plan.ApprovedRule, desk.reference)) Invalidate();
            }

            void ShowMode(bool tasks)
            {
                recordPane.Visibility = tasks ? Visibility.Collapsed : Visibility.Visible;
                work.Visibility = tasks ? Visibility.Visible : Visibility.Collapsed;
            }

            internal void Switch(bool tasks)
            {
                if (!desk.CanSwitch) return;
                desk.PausePreview();
                ShowMode(tasks);
                if (tasks) { UpdateRule(); ask.Focus(); }
                else if (!desk.blocked && desk.windows.ItemsSource == null) desk.RefreshWindows();
                ((ScrollViewer)desk.panel.Content).ScrollToTop();
                RefreshMode();
            }

            void UpdateRule()
            {
                bool offered = desk.reference?.Mode == ReplayFileLessonMode.StableColumns &&
                    request?.Intent == ReplayIntent.Copy && request.Extension is ".csv" or ".tsv";
                restrict.Visibility = offered ? Visibility.Visible : Visibility.Collapsed;
                if (!offered) restrict.IsChecked = false;
                else restrict.ToolTip = desk.reference.Description;
            }

            void Invalidate()
            {
                plan = null;
                cleanup = false;
                lastPhoto = null;
                collect.Visibility = Visibility.Collapsed;
                ClearGallery();
                apply.IsEnabled = true;
                results.ItemsSource = null;
                results.Visibility = apply.Visibility = review.Visibility = storage.Visibility = show.Visibility = Visibility.Collapsed;
                status.Text = "Ready to preview";
                detail.Text = "Try “Copy .ipa from Downloads to Desktop” or “Найди .pdf в документах”.";
            }

            internal void Open(string text, ReplayRequest next)
            {
                Switch(true);
                Invalidate();
                switching = true;
                try
                {
                    ask.Text = draft = text;
                    request = next;
                    if (!next.FromSearch)
                    {
                        lastSearch = null;
                        Previous = null;
                        again.Visibility = Visibility.Collapsed;
                    }
                    from.Text = next.Source;
                    source.IsEnabled = !next.FromSearch;
                    to.Text = next.Destination;
                    fields.Visibility = next.Intent == ReplayIntent.RedditDraft ? Visibility.Collapsed : Visibility.Visible;
                    source.Visibility = next.Intent == ReplayIntent.Photos ? Visibility.Collapsed : Visibility.Visible;
                    target.Visibility = next.Writes || next.Intent == ReplayIntent.Photos ? Visibility.Visible : Visibility.Collapsed;
                    UpdateRule();
                }
                finally { switching = false; }
                Preview();
            }

            void Preview()
            {
                if (!desk.CanSwitch) return;
                if (draft != ask.Text)
                {
                    var parsed = ReplayRequest.Parse(ask.Text, Previous);
                    if (parsed == null) { Invalidate(); status.Text = "I couldn’t match this task"; return; }
                    Open(ask.Text, parsed);
                    return;
                }
                Invalidate();
                if (request == null) return;
                if (PreviewWeb()) return;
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
                if (!desk.DoingTask) return;
                desk.taskJob.Cancel();
                status.Text = "Stopping…";
                stop.IsEnabled = false;
            }

            bool Current(CancellationTokenSource job) => desk.taskPanel == this && !desk.disposed && desk.taskJob == job;

            CancellationTokenSource StartJob()
            {
                var job = desk.taskJob = new CancellationTokenSource();
                inputs.IsEnabled = results.IsEnabled = gallery.IsEnabled = false;
                collect.Visibility = Visibility.Collapsed;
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
                    plan.ApprovedRule != null && !ReferenceEquals(plan.ApprovedRule, desk.reference))) return;
                using var job = StartJob();
                var progress = new Progress<string>(text => { if (Current(job) && !job.IsCancellationRequested) status.Text = text; });
                var task = new ReplayRequest(request.Intent, request.Extension, from.Text, to.Text);
                var rule = restrict.IsChecked == true ? desk.reference : null;
                status.Text = cleanup ? "Checking selected files…" : write ? "Verifying files…" : "Scanning local files…";
                detail.Text = cleanup ? "Stop prevents further removals." : write ? "Stop keeps completed files." : "No files changed.";
                try
                {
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
                         !write && !task.Writes && plan.Files.Count > 0) && !plan.Partial && plan.ApprovedRule == null)
                    {
                        Previous = task;
                        if (task.Intent == ReplayIntent.Find)
                        {
                            lastSearch = plan;
                            collect.Visibility = Visibility.Visible;
                        }
                        again.Content = $"Repeat {task.Intent} {task.Extension}".TrimEnd();
                        again.ToolTip = "Preview again with fresh files. Type “same for .pdf” to change the file type.";
                        again.Visibility = Visibility.Visible;
                    }
                }
                catch (Exception e)
                {
                    if (!Current(job)) return;
                    bool removing = cleanup;
                    Invalidate();
                    status.Text = e is OperationCanceledException ? "Stopped" : "Could not finish";
                    detail.Text = removing ? "Measure the cache again to see the current files." :
                        write ? "Check both folders before trying again." :
                        rule != null ? "Choose an accessible folder with up to 12 reports and a different destination." :
                        "Choose existing local folders on fixed drives. The source and destination must differ.";
                }
                finally { EndJob(job); }
            }

            void Render(bool written)
            {
                bool selectable = (plan.Request.Writes || cleanup) && !written;
                status.Text = written ? $"{(plan.Stopped ? "Stopped   ·   " : "")}{plan.Verified} verified   ·   {plan.Failed} unverified" :
                    $"{(plan.Partial ? "First " : "")}{plan.Found:N0} {(plan.Found == 1 ? "file" : "files")}   ·   {ReplayFilePlan.Size(plan.Bytes)}";
                detail.Text = (plan.Skipped > 0 ? $"Skipped {plan.Skipped:N0} inaccessible or excluded items. " : "") +
                    (plan.Partial ? "Partial scan. Narrow the folder to see more. " : "") +
                    (plan.Found > plan.Files.Count ? $"Showing the largest {plan.Files.Count}. " : "") +
                    (written ? "Preview again to use the current files." : selectable ? "Existing files are never replaced." :
                    plan.Request.Intent == ReplayIntent.Measure ? "Review cleanup in Windows Storage. Nothing was deleted." :
                    "Select a file or ask “Copy them to Desktop”.");
                if (!written && request.FromSearch) detail.Text = "Only files from your previous search. Existing files are kept.";
                if (cleanup)
                {
                    status.Text = written ? $"{(plan.Stopped ? "Stopped   ·   " : "")}{plan.Verified} removed   ·   {plan.Failed} unconfirmed" :
                        $"Review {plan.Stale.Count} old {plan.CacheExtension} files";
                    detail.Text = written ? "Preview again to measure the remaining files." :
                        "File dates are over 14 days old. Selected files will be deleted permanently. Preview again to cancel.";
                }
                results.ItemsSource = null;
                var row = new FrameworkElementFactory(selectable ? typeof(CheckBox) : typeof(TextBlock));
                row.SetBinding(selectable ? ContentControl.ContentProperty : TextBlock.TextProperty, new Binding("Summary"));
                row.SetBinding(ToolTipProperty, new Binding("Path"));
                row.SetResourceReference(ForegroundProperty, "Text");
                if (selectable)
                {
                    row.SetBinding(IsEnabledProperty, new Binding("Available"));
                    row.SetBinding(System.Windows.Controls.Primitives.ToggleButton.IsCheckedProperty,
                        new Binding("Selected") { Mode = BindingMode.TwoWay, UpdateSourceTrigger = UpdateSourceTrigger.PropertyChanged });
                    row.AddHandler(CheckBox.ClickEvent, new RoutedEventHandler((_, _) => UpdateSelection()));
                }
                results.ItemTemplate = new DataTemplate { VisualTree = row };
                var displayed = cleanup ? plan.Stale : plan.Files;
                results.ItemsSource = displayed;
                results.Visibility = displayed.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
                if (selectable) { apply.Visibility = Visibility.Visible; UpdateSelection(); }
                else if (plan.Request.Intent == ReplayIntent.Measure)
                {
                    if (!cleanup && plan.Stale.Count > 0)
                    {
                        review.Content = $"Review {plan.Stale.Count} old {plan.CacheExtension}";
                        review.Visibility = Visibility.Visible;
                    }
                    storage.Visibility = Visibility.Visible;
                }
                else if (!written && plan.Files.Count > 0) { show.Visibility = Visibility.Visible; results.SelectedIndex = 0; }
            }

            void UpdateSelection()
            {
                var chosen = (cleanup ? plan.Stale : plan.Files).Where(f => f.Available && f.Selected).ToArray();
                long total = chosen.Sum(f => f.Bytes);
                bool enough = plan.Request.Intent != ReplayIntent.Copy || total <= plan.Free;
                apply.Content = enough ? $"{plan.Request.Intent} {chosen.Length:N0}   ·   {ReplayFilePlan.Size(total)}" :
                    $"Need {ReplayFilePlan.Size(total)}   ·   {ReplayFilePlan.Size(plan.Free)} free";
                apply.IsEnabled = chosen.Length > 0 && enough;
                if (cleanup) apply.Content = chosen.Length == 0 ? "Choose files to remove" :
                    $"Delete {chosen.Length} permanently   ·   {ReplayFilePlan.Size(total)}";
            }
        }
    }
}
