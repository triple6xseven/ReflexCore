using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Forms = System.Windows.Forms;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    Action stopReflexBatch;
    Func<BatchInput, bool> addShelfInput;
    Func<long, string> previewAgentPng;
    Action revokeAgentPng;
    long batchRevision;

    sealed class BatchInput
    {
        internal readonly string Path, Collection, Item;
        internal readonly long Revision;
        internal bool FromShelf => Collection != null;

        internal BatchInput(string path, string collection = null, string item = null, long revision = 0)
        {
            Path = path;
            Collection = collection;
            Item = item;
            Revision = revision;
        }
    }

    string OfferShelfFile(ShelfItem item, string collection, long revision)
    {
        if (item == null || string.IsNullOrEmpty(collection) || revision <= 0 ||
            item.Kind != "file" || item.Bytes is < 1 or > 8388608 ||
            !item.Path.EndsWith(".webp", StringComparison.OrdinalIgnoreCase))
            return "Choose a local WebP up to 8 MiB.";
        SelectPage(0);
        if (addShelfInput == null || !addShelfInput(new BatchInput(item.Path, collection, item.Id, revision)))
            return "Batch is busy, full or already contains this file. Check the list in Agent.";
        logs.Record(OperationalEvent.ShelfBatchAdded);
        return null;
    }

    void AddReflexBatch(StackPanel content)
    {
        const int limit = 16;
        var panel = new StackPanel();
        var section = new Expander { Header = "Reflex Batch", Content = panel };
        var inputs = new List<BatchInput>();
        var details = new List<TextBlock>();
        var rows = new StackPanel();
        var inputLabel = Detail("");
        var output = new TextBox { MaxLength = 32767 };
        output.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(output, "Output folder");
        var compression = new ComboBox
        {
            ItemsSource = new[] { "Fast", "Balanced", "Small" }, SelectedIndex = 1,
            MinWidth = 115, Margin = new Thickness(7, 0, 0, 0),
            ToolTip = "All settings are lossless. Small may take longer and a PNG can be larger than its source."
        };
        AutomationProperties.SetName(compression, "PNG compression");
        var naming = new ComboBox
        {
            ItemsSource = new[] { "Original name", "01-name", "Name and size", "Custom" },
            SelectedIndex = 0, MinWidth = 136, Margin = new Thickness(7, 0, 0, 0)
        };
        AutomationProperties.SetName(naming, "PNG names");
        var custom = new StackPanel { Visibility = Visibility.Collapsed };
        var pattern = new TextBox { MaxLength = 128, Text = "{n}-{name}" };
        pattern.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(pattern, "PNG name template");
        Space(custom, pattern, 5);
        Space(custom, Detail("Combine text with {name}, {n}, {width} or {height}. Numbering starts at 01. We add .png.", 12), 2);
        var status = Detail("");
        AutomationProperties.SetName(status, "Batch status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var progress = new ProgressBar { Height = 4, Visibility = Visibility.Collapsed };
        progress.SetResourceReference(Control.ForegroundProperty, "Accent");
        AutomationProperties.SetName(progress, "Batch progress");
        BatchReceipt[] approvals = null;
        bool agentPreview = false;
        CancellationTokenSource active = null;
        Border drop = null;
        Button clear = null, preview = null, convert = null, stop = null;
        Button check = null, forget = null;
        const string keepLabel = "Keep verified results on Shelf for 24 hours";
        var keep = new Sw(false) { Content = keepLabel };
        var shelfStatus = Detail("");
        var shelfRows = new StackPanel();
        bool closeAfterStop = false, checkingShelf = false;

        Space(panel, Heading("WebP → PNG", 15), 6);
        Space(panel, Detail("Choose up to 16 local, static WebP images. Preview checks each file and destination. Originals stay in place and existing files are never replaced."), 4);
        var source = new WrapPanel();
        var choose = LivingButton("Choose WebP files…", PickImages);
        clear = LivingButton("Clear list", () => { inputs.Clear(); UpdateRows(); });
        var destination = LivingButton("Choose output folder…", PickDestination);
        foreach (var button in new[] { choose, clear, destination })
        {
            button.Margin = new Thickness(0, 0, 7, 4);
            source.Children.Add(button);
        }
        Space(panel, source, 6);
        drop = new Border { Child = inputLabel, AllowDrop = true, Padding = new Thickness(10, 7, 10, 7),
            BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(8) };
        drop.SetResourceReference(Border.BackgroundProperty, "LivingWell");
        drop.SetResourceReference(Border.BorderBrushProperty, "LivingLine");
        AutomationProperties.SetName(drop, "WebP input files");
        drop.DragOver += (_, e) =>
        {
            e.Handled = true;
            e.Effects = active == null && (e.AllowedEffects & DragDropEffects.Copy) != 0 &&
                e.Data.GetDataPresent(DataFormats.FileDrop, false) ? DragDropEffects.Copy : DragDropEffects.None;
        };
        drop.Drop += (_, e) =>
        {
            e.Handled = true;
            e.Effects = DragDropEffects.None;
            if (active != null || (e.AllowedEffects & DragDropEffects.Copy) == 0) return;
            try
            {
                if (e.Data.GetData(DataFormats.FileDrop, false) is string[] files && AddFiles(files))
                    e.Effects = DragDropEffects.Copy;
            }
            catch (Exception error) when (PickerError(error)) { status.Text = "Use Choose WebP files to select local images."; }
        };
        Space(panel, drop, 2);
        Space(panel, Detail("Output folder", 12), 5);
        Space(panel, output, 2);
        var options = new WrapPanel();
        options.Children.Add(Detail("PNG compression"));
        options.Children.Add(compression);
        var names = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(12, 0, 0, 0) };
        names.Children.Add(Detail("PNG names"));
        names.Children.Add(naming);
        options.Children.Add(names);
        Space(panel, options, 6);
        panel.Children.Add(custom);
        Space(panel, Detail("Up to 8 MiB and 4K UHD (8,294,400 pixels), with up to 8,192 per side. Animation and color or orientation metadata are unsupported. PNG size may increase.", 12), 5);
        AutomationProperties.SetName(keep, keepLabel);
        Space(panel, keep, 6);
        Space(panel, Detail("This conversion only. The first saved reference replaces your previous list.", 12), 2);

        var review = new StackPanel();
        var actions = new WrapPanel();
        preview = LivingButton("Preview conversion", () => _ = ProcessBatch(false));
        convert = LivingButton("Convert to PNG", () => _ = ProcessBatch(true), true);
        stop = LivingButton("Stop batch", StopBatch);
        foreach (var button in new[] { preview, convert, stop })
        {
            button.Margin = new Thickness(0, 0, 7, 4);
            actions.Children.Add(button);
        }
        Space(review, actions, 6);
        Space(review, progress, 2);
        Space(review, status, 5);
        Space(review, new ScrollViewer { Content = rows, MaxHeight = 270, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }, 4);
        panel.Children.Add(review);
        var shelfActions = new WrapPanel();
        check = LivingButton("Check saved results", () => _ = ReviewShelf(false));
        forget = LivingButton("Forget references", () => _ = ReviewShelf(true));
        AutomationProperties.SetName(shelfStatus, "Shelf status");
        AutomationProperties.SetLiveSetting(shelfStatus, AutomationLiveSetting.Polite);
        foreach (var button in new[] { LivingButton("Show Shelf", ShowShelfWidget, true), check, forget })
        {
            button.Margin = new Thickness(0, 0, 7, 4);
            shelfActions.Children.Add(button);
        }
        Space(panel, Heading("Shelf", 15), 9);
        Space(panel, Detail("Show Shelf to collect local files or import saved results. Check and Forget apply only to the last saved Batch list. Your files stay in place.", 12), 3);
        Space(panel, shelfActions, 5);
        Space(panel, shelfStatus, 2);
        Space(panel, new ScrollViewer { Content = shelfRows, MaxHeight = 180, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }, 4);
        Space(content, section, 4);
        output.TextChanged += (_, _) => InvalidatePreview();
        compression.SelectionChanged += (_, _) => InvalidatePreview();
        naming.SelectionChanged += (_, _) =>
        {
            custom.Visibility = naming.SelectedIndex == 3 ? Visibility.Visible : Visibility.Collapsed;
            InvalidatePreview();
        };
        pattern.TextChanged += (_, _) => InvalidatePreview();
        stopReflexBatch = StopBatch;
        // The resolver supplies no filenames or authority. Require the exact
        // selection that existed before dispatch, including the output options.
        previewAgentPng = revision =>
        {
            if (active != null) return "Reflex Batch is busy. Wait for it to finish and preview again.";
            if (revision != batchRevision) return "Batch changed. Review the selection and preview the task again.";
            if (inputs.Count == 0) return "Open Shelf, choose a WebP and click Add to Batch. Choose an output folder, then preview again.";
            if (inputs.Count != 1 || !inputs[0].FromShelf)
                return "Keep just one WebP added from Shelf in Reflex Batch, or use Preview conversion for the current list.";
            section.IsExpanded = true;
            if (String.IsNullOrWhiteSpace(output.Text))
            {
                output.BringIntoView();
                return "Choose an output folder in Reflex Batch, then preview the task again.";
            }
            _ = ProcessBatch(false, fromAgent: true);
            return "Review the current checks and proposed output in Reflex Batch.";
        };
        revokeAgentPng = () =>
        {
            // A new brief cannot revoke a manual preview or interrupt a
            // separately confirmed conversion.
            if (!agentPreview) return;
            agentPreview = false;
            if (active != null && !checkingShelf) { StopBatch(); return; }
            approvals = null;
            foreach (var detail in details) detail.Text = "";
            status.Text = "Task changed. Preview the current selection again.";
            Sync();
        };
        addShelfInput = input =>
        {
            if (active != null || inputs.Count >= limit || inputs.Any(i =>
                string.Equals(i.Path, input.Path, StringComparison.OrdinalIgnoreCase))) return false;
            inputs.Add(input);
            section.IsExpanded = true;
            UpdateRows();
            Dispatcher.BeginInvoke(new Action(() => { output.BringIntoView(); output.Focus(); }));
            return true;
        };
        Closing += (_, e) =>
        {
            if (active == null || e.Cancel) return;
            e.Cancel = closeAfterStop = true;
            StopBatch();
        };
        UpdateRows();

        static bool PickerError(Exception error) => BrowserCheckError(error) ||
            error is System.Runtime.InteropServices.ExternalException;

        void PickImages()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Choose local WebP images", Filter = "WebP images|*.webp", Multiselect = true,
                CheckFileExists = true, DereferenceLinks = false, RestoreDirectory = true
            };
            try { if (dialog.ShowDialog(this) == true) AddFiles(dialog.FileNames); }
            catch (Exception error) when (PickerError(error)) { status.Text = "Could not select images. Choose local WebP files."; }
        }

        bool AddFiles(string[] files)
        {
            if (active != null || files.Length == 0) return false;
            if (files.Length > limit - inputs.Count || files.Any(path => String.IsNullOrEmpty(path) ||
                path.Length > 32767 || path.IndexOfAny(Path.GetInvalidPathChars()) >= 0 ||
                !path.EndsWith(".webp", StringComparison.OrdinalIgnoreCase)) ||
                inputs.Select(i => i.Path).Concat(files).Distinct(StringComparer.OrdinalIgnoreCase).Count() != inputs.Count + files.Length)
            {
                status.Text = "Nothing added. Choose up to 16 distinct WebP files in total.";
                return false;
            }
            inputs.AddRange(files.Select(file => new BatchInput(file)));
            UpdateRows();
            return true;
        }

        void PickDestination()
        {
            using var picker = new Forms.FolderBrowserDialog
            {
                Description = "Choose an existing local folder for the new PNG files.", ShowNewFolderButton = false
            };
            try
            {
                var owner = new StudioDialogOwner(new System.Windows.Interop.WindowInteropHelper(this).Handle);
                if (picker.ShowDialog(owner) == Forms.DialogResult.OK) output.Text = picker.SelectedPath;
            }
            catch (Exception error) when (PickerError(error)) { status.Text = "Enter the full path of a local output folder."; }
        }

        void MoveInput(BatchInput input, int offset)
        {
            if (active != null) return;
            int current = inputs.IndexOf(input), next = current + offset;
            if (current < 0 || next < 0 || next >= inputs.Count) return;
            inputs.RemoveAt(current);
            inputs.Insert(next, input);
            UpdateRows();
            status.Text = $"Moved {Path.GetFileName(input.Path)} to {next + 1} of {inputs.Count}. Preview the new order.";
        }

        void UpdateRows()
        {
            rows.Children.Clear();
            details.Clear();
            foreach (var input in inputs)
            {
                string file = input.Path;
                var row = new DockPanel();
                var remove = LivingButton("Remove", () => { inputs.Remove(input); UpdateRows(); });
                remove.ToolTip = "Remove from this list only.";
                AutomationProperties.SetName(remove, "Remove from batch " + Path.GetFileName(file));
                DockPanel.SetDock(remove, Dock.Right);
                remove.Margin = new Thickness(6, 0, 0, 0);
                row.Children.Add(remove);
                int position = details.Count + 1;
                if (inputs.Count > 1)
                {
                    foreach (int offset in new[] { 1, -1 })
                    {
                        bool up = offset == -1;
                        var move = LivingButton(up ? "↑" : "↓", () => MoveInput(input, offset));
                        move.IsEnabled = up ? position > 1 : position < inputs.Count;
                        move.ToolTip = up ? "Move earlier" : "Move later";
                        AutomationProperties.SetName(move, (up ? "Move earlier" : "Move later") + " " + Path.GetFileName(file));
                        move.Margin = new Thickness(4, 0, 0, 0);
                        move.Padding = new Thickness(8, 2, 8, 2);
                        move.MinWidth = 30;
                        DockPanel.SetDock(move, Dock.Right);
                        row.Children.Add(move);
                    }
                }
                row.Children.Add(Detail($"{position}. " + (input.FromShelf ? "From Shelf · " : "") + file, 12));
                Space(rows, row, 7);
                var result = Detail("", 12);
                AutomationProperties.SetName(result, "Batch result " + Path.GetFileName(file));
                Space(rows, result, 2);
                details.Add(result);
            }
            inputLabel.Text = inputs.Count == 0 ? "Or drop WebP files here." : $"{inputs.Count} of {limit} selected · Drop more files here.";
            InvalidatePreview();
        }

        void InvalidatePreview()
        {
            batchRevision++;
            agentPreview = false;
            if (active != null) { StopBatch(); return; }
            approvals = null;
            foreach (var detail in details) detail.Text = "";
            status.Text = inputs.Count == 0 ? "" : String.IsNullOrWhiteSpace(output.Text) ?
                "Choose where to save your PNG files." : "Preview to check the proposed filenames and image details.";
            Sync();
        }

        void Sync()
        {
            bool idle = active == null;
            source.IsEnabled = rows.IsEnabled = output.IsEnabled = compression.IsEnabled = drop.AllowDrop = idle;
            naming.IsEnabled = pattern.IsEnabled = idle;
            keep.IsEnabled = check.IsEnabled = forget.IsEnabled = idle;
            clear.IsEnabled = idle && inputs.Count > 0;
            preview.IsEnabled = idle && inputs.Count > 0 && !String.IsNullOrWhiteSpace(output.Text);
            convert.IsEnabled = idle && approvals != null;
            stop.IsEnabled = !idle && !active.IsCancellationRequested;
            progress.Visibility = idle || checkingShelf ? Visibility.Collapsed : Visibility.Visible;
        }

        void StopBatch()
        {
            if (active == null) return;
            active.Cancel();
            stop.IsEnabled = false;
            if (checkingShelf) shelfStatus.Text = "Stopping…";
            else status.Text = "Stopping… Checking the current result.";
        }

        void FinishOperation()
        {
            active = null;
            checkingShelf = false;
            Sync();
            if (closeAfterStop)
            {
                closeAfterStop = false;
                _ = Dispatcher.BeginInvoke(new Action(Close));
            }
        }

        async Task ReviewShelf(bool remove)
        {
            if (active != null) return;
            batchRevision++;
            using var cancel = new CancellationTokenSource(TimeSpan.FromSeconds(45));
            active = cancel;
            checkingShelf = true;
            shelfRows.Children.Clear();
            shelfStatus.Text = remove ? "Forgetting references…" : "Checking saved results…";
            Sync();
            try
            {
                if (remove)
                {
                    bool removed = await Task.Run(BatchShelf.Forget, cancel.Token);
                    shelfStatus.Text = removed ? "References forgotten. Files preserved." : "No saved references.";
                    if (removed) logs.Record(OperationalEvent.ShelfForgotten);
                    return;
                }
                var list = await Task.Run(BatchShelf.Load, cancel.Token);
                if (list == null) { shelfStatus.Text = "No saved references."; return; }
                int count = list.References.Length, verified = 0;
                for (int i = 0; i < count; ++i)
                {
                    cancel.Token.ThrowIfCancellationRequested();
                    shelfStatus.Text = $"Checking {i + 1} of {count}…";
                    string result = await list.Inspect(projectRoot, i, cancel.Token);
                    cancel.Token.ThrowIfCancellationRequested();
                    if (result != null) verified++;
                    var row = Detail(result ?? $"Item {i + 1} unavailable. The reference may have expired or the file may have changed.", 12);
                    AutomationProperties.SetName(row, $"Shelf item {i + 1}");
                    Space(shelfRows, row, 4);
                }
                if (!list.Matches(await Task.Run(BatchShelf.Load, cancel.Token))) throw new IOException();
                shelfStatus.Text = $"{verified} of {count} verified at {DateTime.Now:T}.";
                logs.Record(verified == count ? OperationalEvent.ShelfChecked : OperationalEvent.ShelfUnavailable);
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                shelfRows.Children.Clear();
                shelfStatus.Text = cancel.IsCancellationRequested ? "Shelf operation stopped. Check saved results to confirm." :
                    "Could not confirm the saved list. Check the local settings folder and try again.";
                logs.Record(OperationalEvent.ShelfUnavailable);
            }
            finally { FinishOperation(); }
        }

        async Task ProcessBatch(bool publish, bool fromAgent = false)
        {
            if (active != null || inputs.Count == 0 || (publish && approvals == null)) return;
            batchRevision++;
            agentPreview = fromAgent;
            using var cancel = new CancellationTokenSource();
            active = cancel;
            var approved = approvals;
            approvals = null; // No automatic replay, including after an interrupted publication.
            var ready = new BatchReceipt[inputs.Count];
            int passed = 0, completed = 0;
            BatchShelf shelf = null;
            bool save = publish && keep.On;
            logs.Record(publish ? OperationalEvent.BatchConverting : OperationalEvent.BatchPreviewing);
            ReportBatch(publish, true, false, inputs.Count, 0, 0);
            string folder = output.Text;
            // Match the native spelling of absolute drive paths. Do not resolve
            // relative paths or traverse dot segments on the user's behalf.
            if (folder.Length >= 3 && folder[1] == ':' && folder[2] is '\\' or '/')
                folder = Char.ToUpperInvariant(folder[0]) + @":\" + String.Join(@"\",
                    folder.Substring(3).Split(new[] { '\\', '/' }, StringSplitOptions.RemoveEmptyEntries));
            string mode = ((string)compression.SelectedItem).ToLowerInvariant();
            string recipe = naming.SelectedIndex switch
            {
                0 => null,
                1 => "{n}-{name}",
                2 => "{name}-{width}x{height}",
                _ => pattern.Text
            };
            var targets = new Dictionary<string, int>(StringComparer.OrdinalIgnoreCase);
            progress.Maximum = inputs.Count;
            progress.Value = 0;
            foreach (var detail in details) detail.Text = "Waiting…";
            Sync();
            try
            {
                if (save)
                {
                    keep.Put(false);
                    shelfRows.Children.Clear();
                    shelfStatus.Text = "Waiting for a verified PNG…";
                    try { shelf = BatchShelf.Begin(); }
                    catch (Exception error) when (BrowserCheckError(error))
                    {
                        shelfStatus.Text = "Shelf unavailable. Conversion will continue without saving references.";
                    }
                }
                for (int i = 0; i < inputs.Count && !cancel.IsCancellationRequested; i++)
                {
                    status.Text = $"{(publish ? "Converting" : "Checking")} {i + 1} of {inputs.Count} · {Path.GetFileName(inputs[i].Path)}";
                    var detail = details[i];
                    try
                    {
                        var receipt = await BatchFile(projectRoot, inputs[i], folder, mode, recipe, i + 1,
                            publish ? approved[i] : null, shelf?.Run, cancel.Token);
                        if (!publish) cancel.Token.ThrowIfCancellationRequested();
                        if (receipt.Status == "failed") detail.Text = receipt.Reason;
                        else if (receipt.Status == "unconfirmed") detail.Text = "Unconfirmed. Check the output before retrying. " + receipt.Reason;
                        else if (!publish && targets.TryGetValue(receipt.Output, out int other))
                        {
                            // Mark every colliding row, including the first one.
                            if (ready[other] != null) passed--;
                            ready[other] = null;
                            details[other].Text = detail.Text = $"Both rows produce {Path.GetFileName(receipt.Output)}. Use a number or remove a file.";
                        }
                        else
                        {
                            passed++;
                            if (!publish) targets.Add(receipt.Output, i);
                            ready[i] = receipt;
                            string bytes = publish ? $" → {receipt.OutputBytes:N0} B" : "";
                            detail.Text = $"{(publish ? "Verified" : "Ready")} · {Path.GetFileName(receipt.Output)} · " +
                                $"{receipt.Width} × {receipt.Height}{(receipt.Alpha ? " · alpha" : "")} · {receipt.SourceBytes:N0} B{bytes}";
                            if (fromAgent) detail.Text += "\nProposed output " + receipt.Output;
                            if (shelf != null)
                            {
                                try
                                {
                                    shelf = await Task.Run(() => shelf.Save(receipt.Reference));
                                    shelfStatus.Text = $"{shelf.References.Length} saved on Shelf.";
                                }
                                catch (Exception error) when (BrowserCheckError(error))
                                {
                                    // A Shelf failure must never downgrade a separately verified conversion.
                                    shelf = null;
                                }
                            }
                        }
                    }
                    catch (Exception error) when (BrowserCheckError(error))
                    {
                        detail.Text = publish ? "Result unconfirmed. Inspect the output folder before trying again." :
                            cancel.IsCancellationRequested ? "Preview stopped." : "Could not confirm the preview. Check this file and the runtime.";
                    }
                    completed++;
                    progress.Value = completed;
                    ReportBatch(publish, true, cancel.IsCancellationRequested, inputs.Count, completed, passed);
                    if (publish && passed != completed) break;
                }
                for (int i = completed; i < inputs.Count; i++) details[i].Text = "Not processed.";
                bool all = passed == inputs.Count;
                if (!publish && all && !cancel.IsCancellationRequested) approvals = ready;
                string prefix = cancel.IsCancellationRequested ? "Stop requested. " : "";
                status.Text = prefix + (publish ? $"{passed} of {inputs.Count} PNG files verified." +
                    (all ? " Originals preserved." : " Check the results below before another preview.") :
                    approvals != null ? $"{passed} ready. Review the list, then choose Convert to PNG." :
                    $"{passed} of {inputs.Count} ready. Review the list and preview again.");
                if (save)
                {
                    if (passed == 0) shelfStatus.Text = "No new references saved. The previous list is unchanged.";
                    else if (shelf == null) shelfStatus.Text = "Could not confirm all references. Check saved results before relying on Shelf.";
                    logs.Record(shelf != null && passed > 0 ? OperationalEvent.ShelfSaved : OperationalEvent.ShelfUnavailable);
                }
                logs.Record(cancel.IsCancellationRequested ? OperationalEvent.BatchStopped :
                    !all ? OperationalEvent.BatchFailed : publish ? OperationalEvent.BatchVerified : OperationalEvent.BatchPreviewed);
            }
            finally
            {
                ReportBatch(publish, false, cancel.IsCancellationRequested, inputs.Count, completed, passed);
                FinishOperation();
            }
            if (fromAgent && !cancel.IsCancellationRequested && agentPreview)
            {
                // The path can wrap after the worker finishes. Reveal the row and
                // its confirmation together, only for the same visible proposal.
                long revision = batchRevision;
                _ = Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, new Action(() =>
                {
                    if (revision == batchRevision && agentPreview && active == null && review.IsVisible)
                        review.BringIntoView();
                }));
            }
        }
    }

    sealed class BatchReceipt
    {
        public string Status, Reason, Proof, Output, Reference;
        public int Width, Height, SourceBytes, OutputBytes;
        public bool Alpha;
    }

    static async Task<BatchReceipt> BatchFile(string root, BatchInput input, string folder, string compression,
        string pattern, int position, BatchReceipt preview, string run, CancellationToken token)
    {
        string source = input.Path;
        object wireSource = input.FromShelf ? new
        {
            owner = await Task.Run(BatchShelf.ExistingOwner, token),
            revision = input.Revision, id = input.Collection, item = input.Item
        } : source;
        var request = new Dictionary<string, object>
        {
            ["source"] = wireSource, ["folder"] = folder, ["compression"] = compression,
            ["action"] = preview == null ? "preview" : "convert"
        };
        if (preview != null) request.Add("expected", preview.Proof);
        if (pattern != null) request.Add("naming", new { pattern, position });
        if (run != null) request.Add("run", run);
        const int limit = 256 * 1024;
        var codec = new JavaScriptSerializer { MaxJsonLength = limit, RecursionLimit = 3 };
        byte[] line = Encoding.UTF8.GetBytes(codec.Serialize(request) + "\n");
        if (line.Length > 65536) throw new InvalidDataException();
        string reply = await MediaReply(root, "webp-png", line, limit, 60000, token);
        if (codec.DeserializeObject(reply) is not Dictionary<string, object> data ||
            (data.Count != 10 && !(run != null && data.Count == 11 && data.ContainsKey("reference"))) ||
            !data.TryGetValue("status", out var state) || state is not string status ||
            !data.TryGetValue("reason", out var text) || text is not string reason || reason.Length > 512 || reason.Any(Char.IsControl) ||
            !data.TryGetValue("expected", out var expected) || expected is not string proof ||
            !data.TryGetValue("output", out var path) || path is not string output ||
            !data.TryGetValue("source_bytes", out var size) || size is not int sourceBytes ||
            !data.TryGetValue("output_bytes", out var saved) || saved is not int outputBytes ||
            !data.TryGetValue("width", out var x) || x is not int width ||
            !data.TryGetValue("height", out var y) || y is not int height ||
            !data.TryGetValue("alpha", out var transparent) || transparent is not bool alpha ||
            !data.TryGetValue("sha256", out var digest) || digest is not string hash)
            throw new InvalidDataException();
        if (status == "failed")
        {
            if (String.IsNullOrWhiteSpace(reason) || proof != "" || output != "" || hash != "" ||
                width != 0 || height != 0 || sourceBytes != 0 || outputBytes != 0 || alpha) throw new InvalidDataException();
            return new BatchReceipt { Status = status, Reason = reason };
        }
        const string sha256 = @"\A[a-f0-9]{64}\z";
        string stem = Path.GetFileNameWithoutExtension(source);
        // Independently check the exact leaf. Do not reinterpret braces
        // arriving through the input filename as template tokens.
        string rendered = pattern == null ? stem : Regex.Replace(pattern, @"\{(name|n|width|height)\}", m =>
            m.Groups[1].Value switch
            {
                "name" => stem,
                "n" => position.ToString("00", CultureInfo.InvariantCulture),
                "width" => width.ToString(CultureInfo.InvariantCulture),
                _ => height.ToString(CultureInfo.InvariantCulture)
            });
        if (rendered.Length == 0 || rendered.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)
            throw new InvalidDataException();
        if (!Regex.IsMatch(proof, sha256) || sourceBytes is < 1 or > 8388608 ||
            !MediaDimensions(width, height) || outputBytes > BatchOutputBudget ||
            output != Path.Combine(folder, rendered + ".png") ||
            (preview == null ? status != "ready" || outputBytes != 0 || hash != "" :
                status is not ("verified" or "unconfirmed") || outputBytes < 1 || !Regex.IsMatch(hash, sha256) ||
                proof != preview.Proof || output != preview.Output || width != preview.Width ||
                height != preview.Height || alpha != preview.Alpha || sourceBytes != preview.SourceBytes))
            throw new InvalidDataException();
        string reference = run != null && status == "verified" && data.TryGetValue("reference", out var value) ? value as string : null;
        return new BatchReceipt { Status = status, Reason = reason, Proof = proof, Output = output, Reference = reference,
            Width = width, Height = height, Alpha = alpha, SourceBytes = sourceBytes, OutputBytes = outputBytes };
    }
}
