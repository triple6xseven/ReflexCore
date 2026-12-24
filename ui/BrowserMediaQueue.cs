using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Threading;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    partial void ShowMediaWidget();

    internal sealed class MediaCommandException : IOException
    {
        internal MediaCommandException(string message) : base(message) { }
    }

    internal sealed class MediaQueueState
    {
        public string Reason, Automatic, Warning;
        public bool Active, Paused;
        public MediaQueueJob[] Jobs;

        // A view over native positions. Keep recent history in receipt order.
        public IEnumerable<MediaQueueJob> ByDownload => Jobs.OrderBy(job =>
            job.Status is "downloading" or "verifying" or "cancelling" ? 0 : job.Position > 0 ? job.Position : int.MaxValue);
    }

    internal static async Task<MediaQueueState> MediaCommand(string root, string operation, byte[] request = null)
    {
        if (operation is not ("media-status" or "recover-png" or "queue-png" or "auto-enable" or "auto-update" or "auto-disable" or
            "pause-media" or "resume-media" or "stop-media" or "media-priority" or "cancel-media") ||
            (operation is "queue-png" or "auto-enable" or "auto-update" or "media-priority" or "cancel-media") != (request != null))
            throw new ArgumentException();
        const int limit = 128 * 1024;
        var reply = await MediaReply(root, operation, request, limit, operation == "recover-png" ? 60000 : 10000, default);
        var state = DecodeMediaState(reply);
        if (((operation is "auto-disable" or "stop-media") && state.Automatic != "Off") ||
            (operation is ("auto-enable" or "auto-update") && state.Automatic is ("Off" or "Unknown"))) throw new InvalidDataException();
        if (!state.Paused && operation is ("queue-png" or "resume-media"))
        {
            // The native queue owns the lock, stop state and lifetime. Closing a view
            // must never terminate a background download or launch an extra retry.
            try
            {
                using var process = System.Diagnostics.Process.Start(MediaStart(root, "run-media")) ?? throw new IOException();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                throw new MediaCommandException("The queue was updated. Check its status and select Resume to start the worker.");
            }
        }
        return state;
    }

    internal static MediaQueueState DecodeMediaState(string reply)
    {
        var json = new JavaScriptSerializer { MaxJsonLength = 128 * 1024, RecursionLimit = 6 };
        if (json.DeserializeObject(reply) is not Dictionary<string, object> data || data.Count != 6 ||
            !data.TryGetValue("status", out var status) || status is not ("ok" or "failed") ||
            !data.TryGetValue("reason", out var message) || message is not string reason ||
            !data.TryGetValue("automatic", out var rule) || rule is not string automatic || String.IsNullOrWhiteSpace(automatic) ||
            !data.TryGetValue("active", out var worker) || worker is not bool active ||
            !data.TryGetValue("paused", out var hold) || hold is not bool paused ||
            !data.TryGetValue("jobs", out var rows) || rows is not object[] jobs || jobs.Length > 50)
            throw new InvalidDataException();
        if (Equals(status, "failed")) throw new MediaCommandException(reason);
        var ids = new HashSet<string>();
        var positions = new HashSet<int>();
        var report = new MediaQueueState { Reason = reason, Automatic = automatic, Active = active,
            Paused = paused, Jobs = new MediaQueueJob[jobs.Length] };
        for (int i = 0; i < jobs.Length; i++)
        {
            if (jobs[i] is not Dictionary<string, object> row || row.Count != (row.ContainsKey("progress") ? 12 : 11) ||
                !row.TryGetValue("id", out var identity) || identity is not string id ||
                !Regex.IsMatch(id, @"\A[a-f0-9]{56}\z") || !ids.Add(id) ||
                !row.TryGetValue("name", out var file) || file is not string name || String.IsNullOrWhiteSpace(name) ||
                !row.TryGetValue("format", out var kind) || kind is not string format ||
                format is not ("png" or "jpg" or "webp") ||
                !(name.EndsWith("." + format, StringComparison.OrdinalIgnoreCase) ||
                  (format == "jpg" && name.EndsWith(".jpeg", StringComparison.OrdinalIgnoreCase))) ||
                !row.TryGetValue("channel", out var mode) || mode is not string channel ||
                channel is not ("manual" or "queue" or "automatic") ||
                !row.TryGetValue("status", out var stage) || stage is not string state ||
                state is not ("queued" or "downloading" or "verifying" or "cancelling" or "verified" or "duplicate" or
                    "interrupted" or "unconfirmed" or "cancelled" or "failed" or "skipped") ||
                !row.TryGetValue("priority", out var rank) || rank is not string priority ||
                priority is not ("high" or "normal" or "low") ||
                !row.TryGetValue("position", out var order) || order is not int position ||
                (state == "queued" ? position < 1 || position > jobs.Length || !positions.Add(position)
                    : position != 0 || priority != "normal") ||
                (state is "queued" or "cancelling" && channel == "manual") ||
                (state == "cancelling" && !active) ||
                !row.TryGetValue("reason", out var detail) || detail is not string description ||
                !row.TryGetValue("bytes", out var size) || size is not int bytes || bytes is < 0 or > 8388608 ||
                (bytes == 0 && state is ("verified" or "duplicate")) ||
                (state == "skipped" && (channel != "automatic" || bytes != 0)) ||
                !row.TryGetValue("width", out var x) || x is not int width ||
                !row.TryGetValue("height", out var y) || y is not int height || !MediaDimensions(width, height))
                throw new InvalidDataException();
            report.Jobs[i] = new MediaQueueJob { Id = id, Name = name, Status = state, Reason = description,
                Recent = i, Format = format == "jpg" ? "JPEG" : format == "webp" ? "WebP" : "PNG",
                Channel = channel == "automatic" ? "Auto" : channel == "queue" ? "Queue" : "Manual",
                Bytes = bytes, Width = width, Height = height, Priority = priority, Position = position };
            if (row.TryGetValue("progress", out var progress))
            {
                if (!active || state != "downloading" || bytes != 0 ||
                    progress is not Dictionary<string, object> sample || sample.Count != 2 ||
                    !sample.TryGetValue("received", out var read) || read is not int received || received is < 0 or > 8388608 ||
                    !sample.TryGetValue("expected", out var expected) ||
                    (expected != null && (expected is not int total || total is < 1 or > 8388608 || total < received)))
                    throw new InvalidDataException();
                report.Jobs[i].Received = received;
                report.Jobs[i].Expected = (int?)expected;
            }
        }
        if (positions.Any(n => n > positions.Count)) throw new InvalidDataException();
        return report;
    }

    static async Task<MediaQueueState> EditMediaJob(string root, string operation, MediaQueueJob job, string priority)
    {
        var cancel = operation == "cancel-media";
        if (cancel ? job.Channel == "Manual" || job.Status is not ("queued" or "downloading") || priority != null :
            operation != "media-priority" || job.Status != "queued" || priority is not ("high" or "normal" or "low"))
            throw new InvalidDataException();
        var json = new JavaScriptSerializer().Serialize(cancel
            ? (object)new { id = job.Id, status = job.Status } : new { id = job.Id, priority });
        try
        {
            var state = await MediaCommand(root, operation, Encoding.UTF8.GetBytes(json + "\n"));
            if (!state.Jobs.Any(j => j.Id == job.Id && j.Name == job.Name && j.Channel == job.Channel &&
                (cancel ? j.Status == (job.Status == "queued" ? "cancelled" : "cancelling") :
                    j.Status == "queued" && j.Priority == priority)))
                throw new InvalidDataException();
            return state;
        }
        catch (Exception error) when (BrowserCheckError(error))
        {
            // A worker can claim this ID while the menu is open. Never replay a
            // write against a row index, filename or substitute download.
            var fresh = await MediaCommand(root, "media-status");
            fresh.Warning = error is MediaCommandException ? error.Message : "Change unconfirmed. Check the refreshed queue.";
            return fresh;
        }
    }

    static Button JobButton(Window owner, MediaQueueJob job, bool compact, Action<string> change, Action cancel)
    {
        bool pending = job.Status == "queued";
        string label = job.Priority == "high" ? "High" : job.Priority == "low" ? "Low" : "Normal";
        var button = new Button
        {
            Content = !pending ? "Downloading ▾" : compact ? $"#{job.Position} · {label} ▾" : $"Priority · {label} ▾",
            Padding = new Thickness(7, 3, 7, 3), MinHeight = 27,
            ToolTip = $"#{job.Position} in queue · {label} priority\nChange the waiting order. The current download continues."
        };
        button.SetResourceReference(StyleProperty, "LivingButton");
        if (!pending) button.ToolTip = "Stop just this background download.";
        else button.ToolTip += "\nYou can also cancel this job.";
        AutomationProperties.SetName(button, pending ? $"Priority for {job.Name}, {label}, queue position {job.Position}"
            : $"Download actions for {job.Name}");
        button.Click += (_, _) =>
        {
            var menu = new ContextMenu { PlacementTarget = button, Placement = PlacementMode.Bottom,
                FontFamily = owner.FontFamily, FontSize = owner.FontSize };
            menu.Resources.MergedDictionaries.Add(owner.Resources);
            menu.SetResourceReference(StyleProperty, "HistoryMenu");
            foreach (string option in pending ? new[] { "High", "Normal", "Low" } : Array.Empty<string>())
            {
                string value = option.ToLowerInvariant();
                var item = new MenuItem { Header = (value == job.Priority ? "✓  " : "     ") + option + " priority",
                    IsChecked = value == job.Priority };
                item.SetResourceReference(StyleProperty, "HistoryItem");
                AutomationProperties.SetName(item, option + " priority");
                item.Click += (_, _) => { if (value != job.Priority) change(value); };
                menu.Items.Add(item);
            }
            if (pending) menu.Items.Add(new Separator());
            var stop = new MenuItem { Header = "Cancel this download" };
            stop.SetResourceReference(StyleProperty, "HistoryItem");
            AutomationProperties.SetName(stop, "Cancel this download");
            stop.Click += (_, _) => cancel();
            menu.Items.Add(stop);
            button.ContextMenu = menu;
            menu.IsOpen = true;
        };
        return button;
    }

    // Both surfaces narrow the local view of the most recent receipt. No
    // queue commands or preference writes are issued while the user types.
    sealed class QueueFilter : DockPanel
    {
        static readonly string[] Stages = { "All states", "Queued", "In progress", "Verified", "Needs review", "Duplicates", "Cancelled", "Skipped" };
        readonly TextBox input = new() { MaxLength = 128, MinWidth = 65, Padding = new Thickness(7, 3, 5, 3), MinHeight = 28 };
        readonly Button states;
        readonly TextBlock count = Detail("", 12);
        readonly Action changed;
        int selected;

        public QueueFilter(Action changed)
        {
            this.changed = changed;
            Margin = new Thickness(0, 5, 0, 0);
            states = Command("", OpenStates);
            var clear = Command("×", Reset);
            clear.ToolTip = "Clear media filters";
            foreach (var button in new[] { clear, states })
            {
                button.SetResourceReference(StyleProperty, "LivingButton");
                button.Padding = new Thickness(7, 3, 7, 3);
                button.MinHeight = 28;
                button.Margin = new Thickness(4, 0, 0, 0);
                SetDock(button, Dock.Right);
                Children.Add(button);
            }
            AutomationProperties.SetName(clear, "Clear media filters");
            AutomationProperties.SetName(states, "Filter media by state");
            states.Content = Stages[0] + " ▾";
            states.ToolTip = "Only changes the displayed list. Download order stays the same.";
            count.VerticalAlignment = VerticalAlignment.Center;
            count.Margin = new Thickness(5, 0, 0, 0);
            AutomationProperties.SetName(count, "Matching media jobs");
            SetDock(count, Dock.Right);
            Children.Add(count);
            var editor = new Grid();
            input.SetResourceReference(StyleProperty, "LivingInput");
            input.SetBinding(Control.FontSizeProperty, new Binding("FontSize") {
                RelativeSource = new RelativeSource(RelativeSourceMode.FindAncestor, typeof(Window), 1) });
            AutomationProperties.SetName(input, "Filter media by filename");
            input.ToolTip = "Find a filename or extension in this list. Escape clears filters.";
            var hint = Detail("Filename", 12);
            hint.TextWrapping = TextWrapping.NoWrap;
            hint.TextTrimming = TextTrimming.CharacterEllipsis;
            hint.Margin = new Thickness(8, 0, 3, 0);
            hint.IsHitTestVisible = false;
            hint.VerticalAlignment = VerticalAlignment.Center;
            editor.Children.Add(input);
            editor.Children.Add(hint);
            Children.Add(editor);
            input.TextChanged += (_, _) =>
            {
                hint.Visibility = input.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
                changed();
            };
            input.PreviewKeyDown += (_, e) =>
            {
                if (e.Key != System.Windows.Input.Key.Escape) return;
                e.Handled = true;
                Reset();
            };
        }

        public void FocusEditor() => input.Focus();

        public void Reset()
        {
            selected = 0;
            states.Content = Stages[0] + " ▾";
            if (input.Text.Length == 0) changed();
            else input.Clear();
        }

        void OpenStates()
        {
            if (Window.GetWindow(this) is not Window window) return;
            var menu = new ContextMenu { PlacementTarget = states, Placement = PlacementMode.Bottom,
                Style = (Style)FindResource("HistoryMenu"), FontFamily = window.FontFamily, FontSize = window.FontSize };
            menu.Resources.MergedDictionaries.Add(window.Resources);
            foreach (var stage in Stages)
            {
                var item = new MenuItem { Header = stage, IsChecked = stage == Stages[selected],
                    Style = (Style)FindResource("HistoryItem") };
                AutomationProperties.SetName(item, "Show " + stage);
                item.Click += (_, _) =>
                {
                    selected = Array.IndexOf(Stages, stage);
                    states.Content = stage + " ▾";
                    changed();
                };
                menu.Items.Add(item);
            }
            states.ContextMenu = menu;
            menu.IsOpen = true;
        }

        public bool Accept(string filename, string status) =>
            filename.IndexOf(input.Text.Trim(), StringComparison.OrdinalIgnoreCase) >= 0 && (selected switch
            {
                1 => status == "queued",
                2 => status is "downloading" or "verifying" or "cancelling",
                3 => status == "verified",
                4 => status is "interrupted" or "unconfirmed" or "failed",
                5 => status == "duplicate",
                6 => status == "cancelled",
                7 => status == "skipped",
                _ => true
            });

        public void CountRows(int matching, int total) => count.Text = $"{matching}/{total}";
    }

    (Expander Section, Action Show, Action Refresh) CreateMediaQueue(Action openChrome)
    {
        var panel = new StackPanel();
        var section = new Expander { Header = "Media Hunter queue", Content = panel };
        var buttons = new WrapPanel();
        var editor = new StackPanel();
        var status = Heading("", 14);
        status.TextWrapping = TextWrapping.Wrap;
        var hint = Detail("");
        var automatic = Detail("");
        AutomationProperties.SetName(automatic, "Automatic collection status");
        var rows = new StackPanel();
        var list = new ScrollViewer { MaxHeight = 250 };
        var groups = new List<(MediaQueueJob Job, StackPanel Body)>();
        MediaQueueJob[] renderedJobs = null;
        var none = Detail("No matching downloads. Clear the filters to see the full queue.");
        Action refreshSubjects = null;
        QueueFilter filter = null;
        filter = new QueueFilter(Filter) { Visibility = Visibility.Collapsed };
        void Filter()
        {
            int visible = 0;
            foreach (var group in groups)
            {
                bool show = filter.Accept(group.Job.Name, group.Job.Status);
                group.Body.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
                if (show) visible++;
            }
            none.Visibility = groups.Count > 0 && visible == 0 ? Visibility.Visible : Visibility.Collapsed;
            filter.CountRows(visible, groups.Count);
            filter.Visibility = groups.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
            refreshSubjects?.Invoke();
        }
        ConfigureScroll(list, rows);
        AutomationProperties.SetName(status, "Media queue status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(list, "Recent image saves");
        var refresh = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        bool busy = false, pending = false, justQueued = false, closed = false;
        int sequence = 0;
        bool Visible() => !closed && panel.IsVisible && WindowState != WindowState.Minimized;
        Button edit = null;
        edit = LivingButton("Edit filters", async () => await Update("auto-filters"));
        edit.Visibility = Visibility.Collapsed;
        edit.ToolTip = "Recheck waiting automatic images and filter new links without restarting the watch.";
        edit.Margin = new Thickness(0, 3, 8, 3);
        buttons.Children.Add(edit);
        var actions = new WrapPanel();
        foreach (var button in new[] {
            LivingButton("Open Chrome tools", openChrome),
            LivingButton("Show widget", () => ShowMediaWidget(), true) })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            actions.Children.Add(button);
        }
        foreach (var (title, command, help) in new[] {
            ("Refresh queue", "media-status", "Read the latest local results."),
            ("Check interrupted", "recover-png", "Verify interrupted saves without downloading again."),
            ("Pause", "pause-media", "Hold pending jobs after the current file finishes."),
            ("Resume", "resume-media", "Start approved pending jobs. Interrupted downloads need a fresh review."),
            ("Disable auto", "auto-disable", "Revoke the page rule and cancel its unfinished downloads."),
            ("Stop queue", "stop-media", "Disable automatic collection and cancel all background jobs. Save image runs separately.") })
        {
            var button = LivingButton(title, async () => await Update(command));
            button.ToolTip = help;
            button.Margin = new Thickness(0, 3, 8, 3);
            buttons.Children.Add(button);
        }
        Space(panel, status, 5);
        Space(panel, automatic, 3);
        Space(panel, hint, 3);
        Space(panel, actions, 4);
        Space(panel, buttons, 0);
        panel.Children.Add(editor);
        panel.Children.Add(filter);
        var subjects = CreateSubjectSearch(() => groups.Where(group => group.Job.Status == "verified" &&
            filter.Accept(group.Job.Name, group.Job.Status)).Select(group => group.Job).OrderBy(job => job.Recent).ToArray());
        refreshSubjects = subjects.Refresh;
        panel.Children.Add(subjects.Section);
        none.Visibility = Visibility.Collapsed;
        Space(panel, none, 3);
        Space(panel, list, 5);

        void Display(MediaQueueState state, string command)
        {
            int queued = state.Jobs.Count(job => job.Status == "queued");
            string mode = state.Paused ? "Queue paused" : state.Active ? "Save active" : queued > 0 ? "Waiting for Resume" : "Idle";
            string count = state.Jobs.Length == 0 ? "No recent saves" :
                $"{queued} queued · {state.Jobs.Count(job => job.Status == "verified")} verified · {state.Jobs.Length} recent";
            status.Text = $"{mode} · {count}";
            automatic.Text = $"Automatic collection · {state.Automatic} · Checked at {DateTime.Now:T}";
            bool editable = state.Automatic is not ("Off" or "Unknown") &&
                !state.Automatic.StartsWith("Expired or complete", StringComparison.Ordinal);
            edit.Visibility = editable ? Visibility.Visible : Visibility.Collapsed;
            if (!editable || command == "auto-update") editor.Children.Clear();
            if (command != "media-status") hint.Text = state.Warning ?? state.Reason;
            else if (state.Jobs.Any(job => job.Status is "interrupted" or "unconfirmed"))
                hint.Text = state.Active ? "Let the current save finish, then choose Check interrupted."
                    : "Check interrupted verifies saved files without downloading. Inspect unconfirmed files before retrying.";
            else if (queued > 0) hint.Text = "Priority changes the waiting order. Equal priorities run oldest first." +
                (state.Paused ? " Choose Resume to continue." : "");
            else if (state.Paused) hint.Text = "Choose Resume to allow pending jobs. Cancelled jobs stay cancelled.";
            else if (state.Automatic.EndsWith("Waiting for Chrome", StringComparison.Ordinal))
                hint.Text = "Choose Watch this page in Chrome. Use Refresh queue or Show widget to see new saves.";
            else if (state.Jobs.Length == 0 && state.Automatic == "Off")
                hint.Text = "Open Chrome tools → Review Chrome image. Send a selection from the extension, then choose Queue image.";
            else if (state.Jobs.FirstOrDefault()?.Status == "skipped")
                hint.Text = "Use the Skipped filter to see why an automatic image was excluded.";
            else if (state.Jobs.Any(job => job.Status == "verified"))
                hint.Text = "Add to Shelf rechecks the saved file. Choose a collection in Shelf and confirm Add here.";
            else hint.Text = "Pause waits for the current file. Stop queue cancels background jobs and turns off automatic collection.";
            var ordered = state.ByDownload.ToArray();
            if (!MediaQueueSnapshot.CanReuse(command, renderedJobs, ordered))
            {
                // A failed/partial rebuild must never qualify a later poll for reuse.
                renderedJobs = null;
                rows.Children.Clear();
                groups.Clear();
                foreach (var job in ordered)
                {
                    var body = new StackPanel();
                    groups.Add((job, body));
                    rows.Children.Add(body);
                    string size = job.Transfer != null ? $" · {job.Transfer}" : job.Bytes > 0 ? $" · {job.Bytes:N0} bytes" : "";
                    string prefix = job.Position > 0 ? $"Queued #{job.Position}" : job.Status;
                    var name = Heading($"{prefix}   ·   {job.Name}", 13);
                    name.TextWrapping = TextWrapping.Wrap;
                    name.ToolTip = "Job " + job.Id;
                    if (job.Position > 0 || job.Status == "verified" || (job.Status == "downloading" && job.Channel != "Manual"))
                    {
                        var row = new DockPanel();
                        Button action;
                        if (job.Status != "verified")
                            action = JobButton(this, job, false, value => _ = Update("media-priority", job, value),
                                () => _ = Update("cancel-media", job));
                        else
                        {
                            action = LivingButton("Add to Shelf", () =>
                            {
                                if (closed) return;
                                ShowShelfWidget();
                                if (!shelfWidget.OfferDownload(job))
                                    hint.Text = "Finish or dismiss the current Shelf selection first.";
                            });
                            action.ToolTip = "Choose a collection and check this download again. The file stays in place.";
                            AutomationProperties.SetName(action, "Add to Shelf: " + job.Name);
                        }
                        action.Margin = new Thickness(8, 0, 0, 0);
                        DockPanel.SetDock(action, Dock.Right);
                        row.Children.Add(action);
                        row.Children.Add(name);
                        Space(body, row, 5);
                    }
                    else Space(body, name, 5);
                    Space(body, Detail($"{job.Channel} · {job.Format} · {job.Width} × {job.Height}{size}   {job.Reason}".TrimEnd(), 12), 1);
                }
                renderedJobs = ordered;
            }
            Filter();
        }

        async Task Update(string command, MediaQueueJob job = null, string priority = null, byte[] filters = null)
        {
            if (closed) return;
            // A priority menu opened before a poll can supersede that read.
            if (busy && ((job == null && filters == null) || !rows.IsEnabled)) { pending = true; return; }
            int request = ++sequence;
            busy = true;
            bool followLaunch = justQueued || command == "resume-media";
            justQueued = false;
            refresh.Stop();
            buttons.IsEnabled = false;
            editor.IsEnabled = command == "media-status";
            rows.IsEnabled = command == "media-status";
            if (command == "auto-update") status.Text = "Rechecking waiting images…";
            else if (command != "auto-filters" && (command != "media-status" || status.Text.Length == 0)) status.Text = command == "recover-png"
                ? "Verifying interrupted saves…" : "Checking the queue…";
            try
            {
                if (command == "auto-filters")
                {
                    editor.Children.Clear();
                    var draft = await RuleEdit.Load(projectRoot);
                    if (closed || request != sequence) return;
                    var form = CreatePageRuleEditor(values => Update("auto-update", filters: draft.Apply(values)), draft);
                    editor.Children.Add(form.Panel);
                    form.Open(draft.Current.Width);
                    if (Visible()) refresh.Start();
                    return;
                }
                var state = job == null ? await MediaCommand(projectRoot, command, filters)
                    : await EditMediaJob(projectRoot, command, job, priority);
                if (closed || request != sequence) return;
                ReportMedia(state);
                if (state.Warning != null) logs.Record(OperationalEvent.MediaFailed);
                else if (command != "media-status") logs.Record(command switch
                {
                    "media-priority" => OperationalEvent.MediaPriority,
                    "cancel-media" => job.Status == "queued" ? OperationalEvent.MediaCancelled : OperationalEvent.MediaCancelling,
                    "pause-media" => OperationalEvent.MediaPaused,
                    "resume-media" => OperationalEvent.MediaResumed,
                    "stop-media" => OperationalEvent.MediaStopped,
                    "recover-png" => OperationalEvent.MediaRecovery,
                    "auto-disable" => OperationalEvent.MediaDisabled,
                    "auto-update" => OperationalEvent.MediaFiltersApplied,
                    _ => OperationalEvent.MediaChanged
                });
                Display(state, command);
                if (Visible() && (state.Active || followLaunch)) refresh.Start();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                if (closed || request != sequence) return;
                logs.Record(OperationalEvent.MediaFailed);
                if (command is "auto-filters" or "auto-update") editor.Children.Clear();
                renderedJobs = null;
                rows.Children.Clear();
                groups.Clear();
                Filter();
                hint.Text = "Use Refresh queue to check the latest result before starting another download.";
                automatic.Text = "Automatic collection · Unconfirmed";
                status.Text = error is MediaCommandException ? error.Message :
                    "Could not confirm the queue state. Refresh before retrying.";
            }
            finally
            {
                if (!closed && request == sequence)
                {
                    busy = false;
                    editor.IsEnabled = rows.IsEnabled = buttons.IsEnabled = true;
                    if (pending) { pending = false; Refresh(); }
                }
            }
        }

        void Refresh()
        {
            if (Visible()) _ = Update("media-status");
            else refresh.Stop();
        }
        void Show()
        {
            justQueued = true;
            if (section.IsExpanded) Refresh();
            else section.IsExpanded = true;
            section.BringIntoView();
        }
        refresh.Tick += (_, _) => { refresh.Stop(); Refresh(); };
        panel.IsVisibleChanged += (_, _) => Refresh();
        StateChanged += (_, _) => Refresh();
        Closed += (_, _) => { closed = true; refresh.Stop(); };
        return (section, Show, Refresh);
    }
}
